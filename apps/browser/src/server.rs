use serde_json::{json, Value};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
include!(concat!(env!("OUT_DIR"), "/ui_assets.rs"));

#[derive(Clone)]
pub struct Journal(Option<Arc<Mutex<File>>>);
impl Journal {
    pub fn open(path: &Path) -> std::io::Result<Self> {
        Ok(Self(Some(Arc::new(Mutex::new(
            OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(path)?,
        )))))
    }
    pub fn disabled() -> Self {
        Self(None)
    }
    pub fn record(&self, event: &str, data: Value) {
        let Some(file) = &self.0 else {
            return;
        };
        let entry = json!({ "timeMs": SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis(), "event": event, "data": data });
        if let Ok(mut f) = file.lock() {
            let _ = writeln!(f, "{entry}");
            let _ = f.flush();
        }
    }
}

pub struct Servers {
    pub ui: String,
    pub fixture: String,
}
impl Servers {
    pub fn start(journal: Journal) -> std::io::Result<Self> {
        let ui = TcpListener::bind("127.0.0.1:0")?;
        let fixture = TcpListener::bind("127.0.0.1:0")?;
        let result = Self {
            ui: format!("http://{}", ui.local_addr()?),
            fixture: format!("http://{}", fixture.local_addr()?),
        };
        for (listener, is_ui) in [(ui, true), (fixture, false)] {
            let log = journal.clone();
            thread::spawn(move || {
                let active = Arc::new(AtomicUsize::new(0));
                for mut stream in listener.incoming().flatten() {
                    if active.fetch_add(1, Ordering::Relaxed) >= 8 {
                        active.fetch_sub(1, Ordering::Relaxed);
                        continue;
                    }
                    let active = active.clone();
                    let log = log.clone();
                    thread::spawn(move || {
                        let _ = serve(&mut stream, is_ui, &log);
                        active.fetch_sub(1, Ordering::Relaxed);
                    });
                }
            });
        }
        Ok(result)
    }
}

fn serve(stream: &mut TcpStream, ui: bool, log: &Journal) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    let mut raw = Vec::new();
    let mut buffer = [0; 4096];
    let header_end = loop {
        let n = stream.read(&mut buffer)?;
        if n == 0 {
            return Ok(());
        }
        raw.extend_from_slice(&buffer[..n]);
        if let Some(i) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        if raw.len() > 16384 {
            return response(stream, 413, "text/plain", b"Too large", "", "");
        }
    };
    let headers = String::from_utf8_lossy(&raw[..header_end]).into_owned();
    let mut parts = headers.lines().next().unwrap_or("").split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("/").split('?').next().unwrap_or("/");
    let length = headers
        .lines()
        .find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.eq_ignore_ascii_case("content-length")
                .then(|| v.trim().parse::<usize>().ok())
                .flatten()
        })
        .unwrap_or(0);
    if length > 4096 {
        return response(stream, 413, "text/plain", b"Too large", "", "");
    }
    while raw.len() < header_end + length {
        let n = stream.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        raw.extend_from_slice(&buffer[..n]);
    }
    if !ui && method == "POST" && path == "/events" {
        if let Some(body) = raw.get(header_end..header_end + length) {
            if let Ok(value) = serde_json::from_slice::<Value>(body) {
                let allowed = [
                    "focus",
                    "blur",
                    "input",
                    "compositionstart",
                    "compositionupdate",
                    "compositionend",
                    "click",
                    "media",
                    "upload",
                    "ready",
                ];
                if value
                    .get("type")
                    .and_then(Value::as_str)
                    .is_some_and(|t| allowed.contains(&t))
                {
                    log.record("fixture", value);
                }
            }
        }
        return response(stream, 204, "text/plain", b"", "", "");
    }
    if method != "GET" && method != "HEAD" {
        return response(stream, 405, "text/plain", b"Method not allowed", "", "");
    }
    let shell_csp = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'none'; frame-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'";
    if ui {
        let route = if path == "/" { "/index.html" } else { path };
        if let Some((_, data)) = UI_ASSETS.iter().find(|(p, _)| *p == route) {
            let mime = if route.ends_with(".js") {
                "text/javascript"
            } else if route.ends_with(".css") {
                "text/css"
            } else {
                "text/html"
            };
            return response(stream, 200, mime, data, shell_csp, "");
        }
    } else {
        if path == "/left" || path == "/right" || path == "/" {
            let side = if path == "/right" { "右侧" } else { "左侧" };
            let body =
                include_str!("../../../fixtures/websites/input.html").replace("{{SIDE}}", side);
            return response(stream, 200, "text/html", body.as_bytes(), "default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; media-src 'self' https://interactive-examples.mdn.mozilla.net; object-src 'none'; frame-src 'none'", "");
        }
        if path == "/download" {
            return response(
                stream,
                200,
                "text/plain",
                "轻量浏览器 M0 下载验证\r\n".as_bytes(),
                "",
                "Content-Disposition: attachment; filename=m0-test.txt\r\n",
            );
        }
        if path == "/download-slow" {
            return slow_download(stream, &headers, method == "HEAD", log);
        }
    }
    response(stream, 404, "text/plain", b"Not found", "", "")
}

// Byte ranges are inclusive; downloads may request bounded subranges after pausing.
fn download_range(value: &str, size: usize) -> Option<(usize, usize)> {
    let (start, end) = value.strip_prefix("bytes=")?.split_once('-')?;
    if start.is_empty() {
        let suffix: usize = end.parse().ok()?;
        return (suffix > 0).then(|| (size.saturating_sub(suffix), size - 1));
    }
    let start: usize = start.parse().ok()?;
    let end = if end.is_empty() {
        size - 1
    } else {
        end.parse::<usize>().ok()?.min(size - 1)
    };
    (start <= end && start < size).then_some((start, end))
}

// A bounded local fixture for exercising the real WebView2 download pipeline.
fn slow_download(
    stream: &mut TcpStream,
    headers: &str,
    head: bool,
    log: &Journal,
) -> std::io::Result<()> {
    const SIZE: usize = 8 * 1024 * 1024;
    let range = headers.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.eq_ignore_ascii_case("range").then_some(value.trim())
    });
    let (start, end) = if let Some(value) = range {
        let Some(bounds) = download_range(value, SIZE) else {
            return response(
                stream,
                416,
                "text/plain",
                b"Range not satisfiable",
                "",
                &format!("Content-Range: bytes */{SIZE}\r\n"),
            );
        };
        bounds
    } else {
        (0, SIZE - 1)
    };
    let partial = if range.is_some() {
        format!("Content-Range: bytes {start}-{end}/{SIZE}\r\n")
    } else {
        String::new()
    };
    let status = if range.is_some() {
        "206 Partial Content"
    } else {
        "200 OK"
    };
    let length = end - start + 1;
    log.record(
        "fixture_download_range",
        json!({"start":start,"end":end,"length":length,"partial":range.is_some(),"head":head}),
    );
    write!(stream,"HTTP/1.1 {status}\r\nContent-Type: application/octet-stream\r\nContent-Length: {length}\r\nAccept-Ranges: bytes\r\nETag: \"m1-fixture-v1\"\r\nContent-Disposition: attachment; filename=m1-slow-test.bin\r\nConnection: close\r\n{partial}\r\n")?;
    if !head {
        let chunk = [0x5au8; 16384];
        let mut remaining = length;
        while remaining > 0 {
            let n = remaining.min(chunk.len());
            stream.write_all(&chunk[..n])?;
            remaining -= n;
            thread::sleep(Duration::from_millis(80));
        }
    }
    Ok(())
}

pub(crate) fn response(
    stream: &mut TcpStream,
    status: u16,
    mime: &str,
    body: &[u8],
    csp: &str,
    extra: &str,
) -> std::io::Result<()> {
    let policy = if csp.is_empty() {
        String::new()
    } else {
        format!("Content-Security-Policy: {csp}\r\n")
    };
    let headers = format!("HTTP/1.1 {status} OK\r\nContent-Type: {mime}; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n{policy}{extra}\r\n", body.len());
    stream.write_all(headers.as_bytes())?;
    stream.write_all(body)
}

pub fn builtin_package() -> plugin_host::Package {
    let mut files = std::collections::BTreeMap::new();
    for (path, bytes) in UI_ASSETS {
        files.insert(path.trim_start_matches('/').to_string(), bytes.to_vec());
    }
    files.insert(
        "manifest.json".into(),
        include_bytes!("../../../plugins/default-shell/manifest.json").to_vec(),
    );
    plugin_host::package_from_assets(files, true)
        .expect("embedded default-shell manifest must be valid")
}

pub fn builtin_tab_bars() -> [plugin_host::Package; 2] {
    [
        include_bytes!("../../../plugins/horizontal-tabs/manifest.json").as_slice(),
        include_bytes!("../../../plugins/vertical-tabs/manifest.json").as_slice(),
    ]
    .map(|manifest| {
        plugin_host::package_from_assets([("manifest.json".into(), manifest.to_vec())].into(), true)
            .expect("embedded tab bar manifest must be valid")
    })
}

pub fn builtin_selection_notes() -> plugin_host::Package {
    plugin_host::package_from_assets(
        [
            (
                "manifest.json".into(),
                include_bytes!("../../../plugins/selection-notes/manifest.json").to_vec(),
            ),
            (
                "index.html".into(),
                include_bytes!("../../../plugins/selection-notes/index.html").to_vec(),
            ),
            (
                "style.css".into(),
                include_bytes!("../../../plugins/selection-notes/style.css").to_vec(),
            ),
            (
                "main.js".into(),
                include_bytes!("../../../plugins/selection-notes/main.js").to_vec(),
            ),
            (
                "sdk.js".into(),
                include_bytes!("../../../packages/plugin-sdk/dist/index.js").to_vec(),
            ),
        ]
        .into(),
        true,
    )
    .expect("embedded selection notes must be valid")
}

pub struct AssetServer {
    pub origin: String,
    stop: Arc<std::sync::atomic::AtomicBool>,
}
impl Drop for AssetServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}
impl AssetServer {
    pub fn start(assets: plugin_host::Assets) -> std::io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        listener.set_nonblocking(true)?;
        let host = listener.local_addr()?.to_string();
        let origin = format!("http://{host}");
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let signal = stop.clone();
        thread::spawn(move || {
            let active = Arc::new(AtomicUsize::new(0));
            while !signal.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        if active.fetch_add(1, Ordering::Relaxed) >= 4 {
                            active.fetch_sub(1, Ordering::Relaxed);
                            continue;
                        }
                        let assets = assets.clone();
                        let host = host.clone();
                        let active = active.clone();
                        thread::spawn(move || {
                            let _ = serve_assets(&mut stream, &host, &assets);
                            active.fetch_sub(1, Ordering::Relaxed);
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(20))
                    }
                    Err(_) => break,
                }
            }
        });
        Ok(Self { origin, stop })
    }
}
fn serve_assets(
    stream: &mut TcpStream,
    host: &str,
    assets: &plugin_host::Assets,
) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    let mut header = Vec::new();
    let mut buf = [0; 2048];
    while !header.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = stream.read(&mut buf)?;
        if n == 0 {
            return Ok(());
        }
        header.extend_from_slice(&buf[..n]);
        if header.len() > 8192 {
            return response(stream, 413, "text/plain", b"Too large", "", "");
        }
    }
    let text = String::from_utf8_lossy(&header);
    let mut line = text.lines().next().unwrap_or("").split_whitespace();
    if line.next() != Some("GET") {
        return response(stream, 405, "text/plain", b"Method not allowed", "", "");
    }
    let route = line
        .next()
        .unwrap_or("")
        .split('?')
        .next()
        .unwrap_or("")
        .trim_start_matches('/');
    let valid_host = text.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.eq_ignore_ascii_case("host").then_some(v.trim())
    }) == Some(host);
    if !valid_host || !plugin_host::safe_path(route) {
        return response(stream, 403, "text/plain", b"Forbidden", "", "");
    }
    let Some(bytes) = assets.get(route) else {
        return response(stream, 404, "text/plain", b"Not found", "", "");
    };
    let mime = match Path::new(route).extension().and_then(|x| x.to_str()) {
        Some("js" | "mjs") => "text/javascript",
        Some("css") => "text/css",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("txt") => "text/plain",
        Some("woff2") => "font/woff2",
        Some("json") => "application/json",
        _ => "text/html",
    };
    let csp="default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; connect-src 'none'; frame-src 'none'; child-src 'none'; worker-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'";
    response(stream,200,mime,bytes,csp,"Cross-Origin-Resource-Policy: same-origin\r\nPermissions-Policy: camera=(), microphone=(), geolocation=(), display-capture=(), usb=(), serial=(), bluetooth=()\r\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plugin_server_limits_origin_paths_and_emits_policy() {
        let package = builtin_package();
        let server = AssetServer::start(package.assets).unwrap();
        let host = server.origin.trim_start_matches("http://");
        let request = |path: &str, authority: &str| {
            let mut stream = TcpStream::connect(host).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            write!(
                stream,
                "GET {path} HTTP/1.1\r\nHost: {authority}\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
            let mut response = String::new();
            stream.read_to_string(&mut response).unwrap();
            response
        };
        let response = request("/index.html?mode=shell", host);
        assert!(response.starts_with("HTTP/1.1 200"));
        assert!(response.contains("connect-src 'none'"));
        assert!(response.contains("Cross-Origin-Resource-Policy: same-origin"));
        assert!(request("/index.html", "evil.test").starts_with("HTTP/1.1 403"));
        assert!(request("/%2e%2e/state.json", host).starts_with("HTTP/1.1 403"));
        assert!(request("/../state.json", host).starts_with("HTTP/1.1 403"));
    }
    #[test]
    fn bounded_and_zero_start_ranges_are_exact() {
        assert_eq!(download_range("bytes=0-15", 100), Some((0, 15)));
        assert_eq!(download_range("bytes=20-39", 100), Some((20, 39)));
    }
    #[test]
    fn open_ended_suffix_and_clamped_ranges() {
        assert_eq!(download_range("bytes=20-", 100), Some((20, 99)));
        assert_eq!(download_range("bytes=-10", 100), Some((90, 99)));
        assert_eq!(download_range("bytes=20-200", 100), Some((20, 99)));
    }
    #[test]
    fn invalid_ranges_do_not_send_a_full_body() {
        for r in [
            "bytes=100-",
            "bytes=40-20",
            "bytes=-0",
            "bytes=0-1,5-6",
            "invalid",
        ] {
            assert_eq!(download_range(r, 100), None);
        }
    }
}
